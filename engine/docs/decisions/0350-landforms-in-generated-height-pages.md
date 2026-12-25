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
3. `landforms::blend` sums `weight x raw` over the generators and divides by the sum of weights where that passes 1. The mean is taken out once per level-18 cell, after the blend. The share of ground without a landform keeps today's noise octaves, so with no generator the pages hold the surface drawn today.
4. Generators stay in Rust. There is no Slang port: nothing on the GPU would call it.
5. Switch: `STW_LANDFORMS` unset or 0 is off, 1 loads `$STW_DATA/derived/terrain/landforms`, a path loads that set. On by default only after a blind verdict.
6. For now `terrain-landforms LAT LON N OUT` writes a square ahead of time. The same page function can run in the page loader later (see Consequences).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Octaves in `cs_generate` | Reaches the mesh and its vertex normals only. The normal tiles, the sun march and every CPU reader need their own copy, each a Slang or Rust twin of each generator to keep in step. The mean of a cell costs 64 more calls per vertex unless it is cached. |
| Displacement in the material pass | Shading only: silhouettes, shadows and plants would not see it. |
| Overlay on the lidar too | Doubles relief that was measured. Below 2 m, which the lidar pages do not hold, is the band lanes' work. |

## Consequences

- Frame cost: no added GPU pass. More pages are resident near the ground outside the lidar, as inside it today.
- Level 23 cells are 1.1 m: relief shorter than 2.2 m is averaged out of the pages.
- Disk: about 3.2 MB per level-19 page of ground (341 pages of 9.2 KB for levels 19 to 23, plus directory entries, estimate from the format). The whole level-19 area would need about 250 GB, so writing ahead of time suits chosen places only. Coverage everywhere needs the page function in the loader threads, with an answer for the CPU queries that need a page at once.
- The set must be rebuilt when the measured pages, the seed or a generator changes.

## How we would know we were wrong

`tests/landforms.rs` fails: the surface moves without generators, a level-18 cell's mean moves, or page borders do not join. Plants float or sink on generated ground in the app. Or a blind critic prefers the noise.
