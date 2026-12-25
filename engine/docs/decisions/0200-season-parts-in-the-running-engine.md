# ADR 0200: A date border changes parts of the running engine; what grows never depends on the date

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** apps/stw, snow-ice, terrain (land albedo), water-lakes, trees-conifer stand, grass, flowers, ecology (alpine ground), clouds. Builds on ADR 0043 (Accepted), amends its load rule.

## Context

A clock step that selects other built data (cloud hour, snow half-day, albedo window, lake month) read that data on a worker and then built a whole new engine on the thread that draws. Reloads in the swarm's logs of tonight: 4.6 to 7.9 s with a frozen picture (nine reloads by lane `winter`, shared RTX PRO 4500 or RTX 4090). ADR 0043 measured 2.2 s on December 12; the layers added since cost the rest. After the build the terrain pages, tree placement, ground grids and light history also start from nothing.

What runs on the main thread in a rebuild. **M** measured (source), **R** read in code, no time known.

| Step | Work | Depends on the date | Owner |
|---|---|---|---|
| Frame graph, about 60 passes, all pipelines | device calls, driver cache | no | render-core |
| Terrain pools, coarse pages pinned to level 9 | R: 16,384 page slots, 131,072 vertex slots | no | terrain |
| `upload_albedo` | R: 3,583 pages of 68 x 68, three `powf` per texel, 66 MB (v6 sets: 12,189 pages) | albedo | terrain |
| Placement reference albedo opened | R: 132 MB read, only when the active set is not June | no | terrain, conifer stand |
| Tree leaves and archetypes | M: 453, 704, 825 ms (winter's logs) | no | trees-broadleaf |
| Snow field and its mips | R: 18 MB | snow | snow-ice |
| Lake raster, mips, fetch map | R: 2816 x 2560, three maps | raster month | water-lakes |
| Cloud field | R: noise volume and columns uploaded; reading was already on a worker | cloud hour | clouds |
| Stars, Milky Way, rock field, ecology fields | R | no | celestial, geology, ecology |
| First frame: conifer map | M: 838, 847 ms (winter) | no | conifer stand |
| First frame: trees, near shrubs | M: 42 to 199 ms, 52 to 75 ms (winter) | no | trees-broadleaf, shrubs |
| First frame: ground grids | M: 420 to 500 ms (valley-floor) | no | materials (cost-steppe has it) |
| First frame: alpine ground, grass anchor | R | snow line only, per frame | ecology, grass |

Almost all of it does not depend on the date.

## Decision

1. **The season key has parts** (`SeasonKey` in apps/stw): albedo, lake raster, snow, clouds. Only a changed part is loaded, and a part that cannot be loaded keeps its old data and its old key.
2. **A part is loaded and uploaded on the worker** into new textures, and the thread that draws only exchanges handles between two frames. This amends ADR 0043, which allowed no GPU objects in the load step: `wgpu::Device` and `Queue` are made for use from several threads, and the upload is most of the apply time. The passes, their `Rc` state, exposure, TAA history, streamed terrain and placed plants stay. No `unsafe impl Send`.
3. **Placement never depends on the date.** What grows and where stones lie is decided from fixed references, as ADR 0082 decided for near conifers. Shores use high water (June), so shrubs do not walk down the shore as a lake falls. Dates change colour, leaves, snow and water level, which are set every frame.
4. **The lake part is the raster, not the month.** Rasters exist for January, June and October; the level already follows the month in each frame.

### Steps

| Step | What | State |
|---|---|---|
| 1 | Clouds and snow swapped in place; shores at high water; lake key by raster, so nine of twelve month steps need nothing | done on swarm/audit-season |
| 2 | Albedo. Sets v1, v5-june and v5-july hold the same pages in the same order (compared level by level), so the atlas can be filled on the worker and exchanged, and resident clusters keep their coordinates. `Terrain.store` becomes an `Arc`, so a `Terrain` with other albedo shares the heights. The stand needs a setter for its forms table and `albedo_centre_doy`. `alpine.rs` must read the July set: its `july()` reads the active set, so tree islands depend on the season | open: terrain, conifer stand, ecology |
| 3 | Lake raster: `Lakes::set_region` with textures filled on the worker; grass and flowers place by the June raster | open: water-lakes, grass, flowers |
| 4 | Delete the rebuild from `tick_clock` | after 2 and 3 |

Until step 4 an albedo border (3 a year) or a lake raster border (3 a year) still builds a new engine.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Build the second engine on a worker, warm it up, swap (73e497c0 on swarm/perf) | Works for every part at once, but needs the `unsafe impl Send` that ADR 0043 rejected, holds two engines in memory for seconds on a 12 GB card, competes for the GPU while warming, and places all plants again. A fallback if step 2 or 3 fails; the lead decides |
| Cross-fade two finished pictures | Hides the swap, not the build, and doubles the frame cost during the fade |
| Fade the data itself between two dates | Better than a cut for snow and clouds, and possible on top of this: both fields bound, one weight. Later |

## Consequences

- A cloud hour in a time lapse and a snow day no longer stop the picture.
- Away from June, willow belts, tree islands and alpine ground at mountain lakes stand up to 0.7 m of water level higher than before.
- A new dated layer must publish a load that runs on any thread and a setter, and may not read the date while placing.
- The cloud swap drops the cloud history and shadow map as a teleport does, so clouds are noisier for some frames.

## How we would know we were wrong

- A frame above 50 ms at a cloud or snow border on an idle machine (`layers/time-slider/tools/season_border.sh`).
- A picture after a step there and back that differs from a fresh start at the same date: some pass keeps dated data outside its setter.
