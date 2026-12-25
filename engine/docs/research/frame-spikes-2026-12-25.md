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
| 17 | `materials/src/lib.rs` ground grids of the steppe | descent below 1,500 m | 420 to 500 ms (M, lane); now on a thread (e37bf808), but a live frame still waits inside its lag window: 13 ms p50 in 60 frames (M) | perf, cost-steppe: open |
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

All on pod 2 (RTX PRO 4500, EPYC 7763, container capped at 31 processors, other lanes on the same card and processors), one binary per pair, `bench/spikes.sh`, frames after 60. **Not the reference machine: read ratios and shares, not absolute ms.**

Pair 2 (merged with swarm 521029e0), `STW_FRAME_WAITS=1` against the default, main thread:

| Section | Waits as before: worst / total | Now: worst / total |
|---|---|---|
| `engine.render`, whole | 230 ms, p99 188 | 76 ms, p99 58 |
| `shrubs.near.set_frame` | 180 ms / 2,271 ms | 1.2 ms / 1.2 ms |
| `wetland.set_frame` | 193 ms / 2,284 ms | under 1 ms in every frame |
| `ground_irradiance` | 33 ms / 59 ms | 55 ms / 61 ms: **no gain shown** |

Pair 1 (swarm 1e2b7bcb) agrees: shrubs 1,287 to 44 ms, wetland 2,031 to 2 ms, sun table 81 to 69 ms in total.

- The flights are not equal. A headless live run starts a frame when the card has finished the last one, and the card was busier in the second flight of pair 2 (GPU p50 24 ms against 106 ms), so it drew 223 frames against 499 and travelled further in each. That makes the "now" column harder for the main thread, not easier.
- The sun table's 55 ms had 0.0 ms of processor time: the main thread waited for its four workers to get a processor. Own threads remove the wait behind background work, which this flight does not separate from a processor cap.
- The tree swap: 14 to 34 ms per swap (pair 1, quieter run), 18 swaps a flight, now on the placement thread. Timed there, not as a before and after of the main thread.

What is left, as the main thread's own processor time per frame (pair 2, now): 16.6 ms in total, of which `graph.run_frame` 6.8 (3.5 of it `submit`), `terrain.prepare_gpu` 2.9, `trees.set_frame` 1.6, `horizon.update` 0.6. `materials.set_frame` still waits, 13 ms p50 in 60 frames, with almost no processor time: its live lag window (17). In pair 1, at a higher load, terrain was 12.5 to 18.7 ms and grass 11 to 16 ms per frame; pair 2 does not repeat that for grass (under 0.1 ms), and I did not find out why.

**Stills.** Old and new broadleaf code at `valley-trees`, `--warm 120`: mean difference 0.036 to 0.041 of 255, two runs of one binary 0.029 to 0.041. `owner`: 0.714 against 0.713. But 2 of 7 `valley-trees` runs came out about 3% darker everywhere, one with each binary: a fault that was there before, sent to camera and audit-bench.

## Tried and taken out

**Holding staging memory.** wgpu gives a staging block back when it is empty, so frames that write a lot can pay for a new block. Isolated test, 48 MiB a frame in 1 MiB writes, p90 of all writes in a frame, without and with 192 MB held: 38.1 and 3.0 ms, 60.5 and 52.4, 33.5 and 4.3, 78.9 and 13.7, 6.4 and 6.2. At 8 MiB a frame there is nothing to gain. It works in isolation in 3 of 5 runs, but I have no measurement of how much the app writes per frame and saw no effect in the app, so it is not in the branch (commit 6f6b4965, reverted). It becomes worth it if the app writes more than about 20 MiB a frame. One write alone is cheap: 1 MiB costs 0.06 to 0.09 ms (`layers/render-core/examples/write_cost.rs`).

## For whoever measures next

- `nproc` on pod 2 says 256, the container gets 31 (`/sys/fs/cgroup/cpu.max`), and it had been throttled 53,002 times. Rayon starts 256 threads there. A stall of about 33 ms with no processor time in any section is probably that. I did not try `RAYON_NUM_THREADS=16`; it should be nearer to the reference machine.
- Next target by size: the materials grids' live wait (17), then the recording and submit of about 7 ms.
