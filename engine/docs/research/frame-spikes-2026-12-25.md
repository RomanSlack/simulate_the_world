# Work on the main thread that makes one frame long (2026-12-25)

The gate is 10.0 ms p99 while the camera flies. A still view hides every item below, because each one happens when the camera, the sun or the date moves.

**R** = read in the code, not run. **M** = measured, with the source of the number. Line numbers are those of swarm commit 40c8a450.

## How to see them

`STW_SPIKES=1` prints one line per section of the main thread that took 1 ms or more (`STW_SPIKES=0.3` sets another limit):

```text
spike: frame 812 trees.set_frame wall 9.31 cpu 9.20 ms
```

`cpu` near `wall` is work. `cpu` far below `wall` is waiting: for the GPU, for another thread, or for a processor. The sections are every layer's `set_frame`, the read-backs, the wait for the GPU, each pass's recording, and the submit (`layers/render-core/src/spikes.rs`). `bench/spikes.sh OUT` plays one live flight (`apps/stw/scripts/spikes.txt`) and ranks the sections.

## The list

"Bounded" means that the code caps the work per frame.

| # | Where | Trigger | Size, time | Owner, state |
|---|---|---|---|---|
| 1 | `apps/stw/src/main.rs:991` season change builds a second engine on the main thread | date change | all pipelines and buffers; the run prints the seconds | audit-season |
| 2 | `terrain-micro/src/talus_pass.rs:266` `wanted()`: a parallel loop on rayon's global pool | every frame | waits behind any background build; 1.3 to 3.3 ms for the whole `set_frame` (M, lane) | cost-boulders, note sent |
| 3 | `terrain-micro/src/talus_pass.rs:290` `insert()`: one write per page of 64 blocks | new tiles | up to 96 tiles a frame, pages not capped (R) | cost-boulders, fast-upload |
| 4 | `atmosphere/src/model.rs:204` `sun_by_height`, called by `engine.rs:1521` `ground_irradiance` | 640 m of flight, or the sun turned 1e-4 rad (1.4 s at clock rate 1, every frame when the clock runs fast) | 16 sun transmittances, in parallel on the global pool, so it also waits behind background builds (R) | **fixed here** |
| 5 | `shrubs/src/near.rs:380` `rx.recv()` 8 frames after the start, live too | every 24 m of travel | the rest of the placement time (R) | **fixed here** |
| 6 | `shrubs/src/near.rs:384` placement in place after a cut, live too | more than 96 m between placements: any low flight faster than about 100 m per placement time, and each descent | the whole placement (R) | **fixed here** |
| 7 | `wetland/src/pass.rs:330` `rx.recv()` when the plants are more than 40 m behind, live too | fast flight at the marsh | the rest of `plants::build` (R) | **fixed here** |
| 8 | `wetland/src/pass.rs:334` all plants uploaded in one frame | every 4 m of travel | up to 400,000 x 32 bytes = 12.8 MB (R, the cap) | cost-wetland, fast-cull-plants |
| 9 | `trees-broadleaf/src/pass.rs:774` `to_placed`, and `:856` the far shadow's instance list, plane fit and buffer | each new anchor cell | every tree within 3 km, twice (R) | **moved to the placement thread here** |
| 10 | `trees-broadleaf/src/pass.rs:873` the loop over all placed trees | every frame | every tree within 3 km (R) | cost-broadleaf |
| 11 | `trees-conifer/stand/src/pass.rs:431` tree map | 700 m of travel | built on a thread, upload cut into `MAP_UPLOAD_FRAMES` pieces: bounded | done, conifer-a |
| 12 | `apps/stw/src/alpine.rs:88` `upload` | a new alpine anchor | 44.7 MB in one frame (fast-upload's figure) | fast-upload, 1 MiB a frame |
| 13 | `apps/stw/src/horizon.rs:292`, `:327` `clear_pages` | the pool of 6,144 pages is full | everything is sent again, 48 pages a frame (R) | fast-upload |
| 14 | `apps/stw/src/horizon.rs:447` `near_ray` reads memory-mapped pages | every frame, fixed number of rays | a cold page is a disk read on the main thread (R) | light |
| 15 | `terrain/src/gpu_select.rs` job setup | fast turns | waited behind background builds, 46 to 56 ms (M, scout-streaming) | done, own threads |
| 16 | `terrain/src/gpu_select.rs:1264` `MAX_EDITS` is an assert | more than 131,072 edits in a frame | stops the app (R) | terrain |
| 17 | `materials/src/lib.rs:353` ground grids of the steppe | descent below 1,500 m | 420 to 500 ms (M, lane) | done by perf (e37bf808); a live frame can still wait inside its lag window |
| 18 | `grass/src/lib.rs:854` `apply_anchor`, `flowers/src/pass.rs:311` `apply` | new window | built on a thread, all of it uploaded in one frame (R) | open, see the ranking |
| 19 | `water-lakes/src/pass.rs:1103` body table, `:1158` mirror upload, `:1208` nearest body | 6 minutes of world time; a new mirror; every frame | the search visits up to 4,096 points per lake every frame (R) | open, see the ranking |
| 20 | `engine.rs:1556` `ground_albedo` | the point below moved a tenth of the disc | about 150 albedo and 288 snow samples (R) | open, see the ranking |
| 21 | `apps/stw/src/runoff.rs:429` catch-up loop | a slow frame during the runoff event | one step per missed tick, so a long frame makes the next one longer (R) | open |
| 22 | weather's ground survey (`weather/src/air.rs:181`, swarm/weather, not merged) | first view, then on a worker | 0.5 s once (M, lane) | start-up, fast-start |
| 23 | creek stones (`apps/stw/src/blocks.rs`, swarm/cost-water) | first set | 127 to 180 ms (M, lane) | cost-water |

No read-back in the live frame waits for the GPU: the histogram, the sky, the terrain requests, the material feedback and the timers all poll (R). The frame itself waits for the GPU only when it is `max_frames_in_flight` ahead (`graph.wait_gpu`).

## What was changed

The pattern is the one already in the repo: a thread builds, the frame takes what is finished, and a deterministic run still waits for the full result at a fixed frame, so stills do not change.

1. **The sun table (4)** runs on the frame's own threads, `stw_render_core::frame_threads()`, scout-streaming's idea made shared.
2. **Near shrubs (5, 6) and marsh plants (7)** are taken when they are ready in a live run. Until then the earlier set stays in use. The very first frame still waits.
3. **The tree swap (9)**: the thread that places the trees also turns them into the drawn list and makes the far shadow's buffer.

`STW_FRAME_WAITS=1` brings back the waits of 1 and 2 for a comparison from one binary.

## Measurements

Pending: no app build was allowed before 00:20.
