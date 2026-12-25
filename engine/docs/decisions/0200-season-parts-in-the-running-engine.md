# ADR 0200: A date border changes parts of the running engine; what grows never depends on the date

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** apps/stw, snow-ice, terrain (land albedo), water-lakes, trees-conifer stand, grass, flowers, ecology (alpine ground), clouds. Builds on ADR 0043 (Accepted), amends its load rule.

## Context

A clock step that selects other built data (cloud hour, snow half-day, albedo window, lake month) read that data on a worker and then built a whole new engine on the thread that draws. Reloads in the logs of tonight: 4.6 to 7.9 s (nine, lane `winter`, shared pod GPUs) and 9.1 s with one frame of 11.8 s (mine, RTX 4090 pod under heavy load). ADR 0043 measured 2.2 s on December 12; I think the layers added since cost most of the rest, but nobody has profiled that. After the build the terrain pages, tree placement, ground grids and light history also start from nothing.

What runs on the main thread in a rebuild. **M** measured (source), **R** read in code, no time known.

| Step | Work | Depends on the date | Owner |
|---|---|---|---|
| Frame graph, about 60 passes, all pipelines | device calls, driver cache | no | render-core |
| Terrain pools, coarse pages pinned to level 9 | R: 16,384 page slots, 131,072 vertex slots | no | terrain |
| `upload_albedo` | R: 3,583 pages of 68 x 68, three `powf` per texel, 66 MB (v6 sets: 12,189 pages) | albedo | terrain |
| Placement reference albedo opened | R: 132 MB read, only when the active set is not June | no | terrain, conifer stand |
| Conifer shoots, tree leaves, archetypes | M: conifers 421 ms at the start (kept for the process), leaves 453 to 825 ms (winter), 506 and 741 ms (mine) | no | trees-conifer, trees-broadleaf |
| Snow field and its mips | R: 18 MB | snow | snow-ice |
| Lake raster, mips, fetch map | R: 2816 x 2560, three maps; M: at most 0.9 to 1.2 s between its two log lines | raster month | water-lakes |
| Cloud field | M: 0.2 s upload; reading was already on a worker | cloud hour | clouds |
| Stars, Milky Way, rock field, ecology fields | R | no | celestial, geology, ecology |
| First frame: conifer map | M: 838, 847 ms (winter), 1,208, 1,226 ms (mine) | no | conifer stand |
| First frame: trees, near shrubs | M: 42 to 77 ms, 52 to 75 ms; the wide tree placement (199 to 364 ms) follows a few frames later | no | trees-broadleaf, shrubs |
| First frame: ground grids | M: 420 to 500 ms (valley-floor), 541, 711 ms (mine) | no | materials (cost-steppe moves it to a worker) |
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


## Measured

`season_border.sh`, one build (2f6ef4326), one run per line, live replay offscreen at 1280x720, RTX 4090, shared, load 150 to 190 on the pod. The albedo step takes the path that every step took before, so it is the "before" of the same run. Longest wall time of a frame in the 3 s before the key and the 4 s after it; most of the 100 ms frames before and after waited for a core on the full pod.

| Step | On the drawing thread | Longest frame before the key | after |
|---|---|---|---|
| 17:50 to 18:20, new cloud field | 0.28 ms | 100 ms | 131 ms |
| Jan 31 to Feb 1 with `--snow`: new snow field and month | 0.23 ms | 100 ms | 117 ms |
| Jun 25 to Jul 25, new albedo: engine built (old path) | 9.09 s | 83 ms | 11,767 ms |
| Mar 1 with `--snow`, no field: engine built, then thrown away (now skipped) | 7.82 s | 100 ms | run ended |

At the cloud swap all 4,503 resident terrain pages stayed, and exposure moved by at most 0.069 EV per frame (0.3 EV in 1.4 s, to the light of the new clouds). At the rebuild residency fell to 384 pages and exposure went 14.85, 14.43, 14.95 EV.

Not measured: an idle machine, the RTX 4070 SUPER, and the picture itself at the swap (no frames were saved; the cloud history restarts there).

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
