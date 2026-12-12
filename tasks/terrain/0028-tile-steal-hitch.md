---
id: terrain-0028
layer: terrain
title: Spin hitch from normal-tile steals (one write_buffer pair per steal)
status: review
owner: claude-agent-terrain5
branch: terrain/0028-tile-steal-hitch
claimed_at: 2026-12-12
depends: [terrain-0026]
metric: valley-view/spin wall frame p99 (spin.txt)
---

## Goal

The owner sees hitches when spinning at the Valley View. lighting-gi-0010 found the wall frame p99 at 17 to 19 ms against a GPU frame of about 4 ms. Find the CPU cost and remove it.

## Finding

- **Where the time went:** on hitch frames, terrain residency took 7.4 ms on average and up to 15 ms. Nearly all of it was residency part 4, the request allocation loop.
- **Cause:** terrain-0026's tile stealing. A fast turn steals 2,000 to 3,000 normal tiles a frame. Each steal cleared the old owner's GPU records with two `queue.write_buffer` calls, about 3 us each. Probed directly, that was 6.1 to 6.9 ms a frame.

## Fix

The job that takes a tile carries the old owner's slot (`GenJob::fine[0][3]`, 1 + slot). The generation pass clears that slot's shading levels (`slot_meta.y` bits 8 and up, `SlotInfo.misc.w`) on the GPU, so the steal costs no CPU buffer writes.

## Results (L40S, vv014 pose, `spin.txt`)

**Unpaced, exclusive lock, over the turns:**

| | Before (two runs) | After (two runs) | Tiles off |
|---|---|---|---|
| Wall frame p99 | 17.0 / 17.7 ms | 12.0 / 14.0 ms | 13.0 ms |
| Frames over 12 ms | 45 / 53 | 14 / 21 | 27 |
| Residency p99 | 8.9 / 9.4 ms | 4.9 / 5.9 ms | |
| Residency max | 14.5 / 13.8 ms | 6.5 / 8.1 ms | |
| Part 4 p99 | 6.7 / 6.5 ms | 2.4 / 2.9 ms | |

With the fix, the cost is the same as with tiles turned off.

**Paced at 60 Hz** (what the owner sees):

| | Before (three runs) | After (two runs) |
|---|---|---|
| Spin frames over 17 ms | 32 to 49 | 25 / 26 |
| Worst frame | 50 ms (two vsyncs missed) | 33 ms (one) |
| Wall frame p99 | 50 ms | 33 ms |

Clocks are low in paced runs, so their times are not comparable to the unpaced table.

**Images:**
- Dive stills (10 frames) are identical to main: 0 pixels over 4 codes, with main repeated also 0.
- vv014 differs from main in 2.0% of pixels. Two runs with the fix differ by 3.7%, so this is inside run-to-run variation. Which clusters hold a tile while the pool is short depends on timing (readback latency); that is pre-existing and noted for terrain-0027.

## Remaining (not fixed here)

- **Hitch frames still exist:** about 11 ms average, unpaced. Their residency is 3 to 3.6 ms, of which page requests take 0.65 to 0.92 and part 4 1.3 to 1.6; present takes about 4 ms.
- **At 60 Hz, 10% of spin frames still miss a vsync.** CPU frame p99 is 12 to 13 ms there.
- **Next candidates:** the request sort and allocation loop over up to 8,192 requests, and the page-request pass. Both scale with how much new ground a 240 deg/s turn reveals.
- **Repro:** `apps/stw --headless --stand 40.684627,-111.79797,145.627,14.637 --eye 5 --fov 16.342 --size 1920x1285 --utc 2008-06-12T00:52 --materials analytic --trees --forest --input-script apps/stw/scripts/spin.txt --pace 1000 --stats S.jsonl`, then `layers/terrain/tools/spin_hitch.py DIR`.

## Residual, investigated (2026-12-12, after the lead's follow-up)

**Present, 4 ms on hitch frames.** There is no blocking readback on the frame path. In the headless replay, `present_ms` is the emulated present: `poll(Wait)` for the GPU frame plus sleep to vblank. It tracks the GPU frame time with correlation 0.96. The only `map_async` calls on the frame path (sky SH9, camera-optics histogram, recorder) use `PollType::Poll`, and the horizon `read_out` is used only by horizon-bench.

So present is GPU frame time, serialised because the app defaults to `--frame-latency 1`. It is 3.2 ms on hitch frames against 1.8 ms on normal frames. The growth is spread over conifers (+0.3), terrain (+0.3), lighting.sun (+0.3), broadleaf (+0.2) and materials (+0.15): more new content in view during a turn, not one pass. `--frame-latency 2` would overlap CPU and GPU in the window (one more frame of input lag). It is not testable headless; worth a 4070 window check.

**Residency, 3 to 3.6 ms on hitch frames.** Probed per section:
- The generation request loop takes up to 4 to 6 ms on frames at the 4,096-job cap, about 1 us per job: hash lookups, `alloc`, page lookups.
- The sort of 8,192 requests takes 0.75 ms.
- The page events take 0.03 to 1.4 ms.
- `take_tile` scans that fail (pool short) take 2 to 3 ms, but only on 10 of 1,200 spin frames.

Two experiments, logged in experiments.jsonl:
- **Bounding the steal search:** inside noise; reverted (the change: a `tile_miss` count of consecutive misses, reset per read-back frame, caps the scan at one circle).
- **Generation cap 2,048:** residency p99 drops 1 ms and wall p99 by 1 to 2 ms, but missing nodes during the turn rise 65% and near-missing p99 goes from 12 to 22. That is a quality trade, so not adopted.

**What would move it:**
- (a) Make the per-job CPU path cheaper: a direct-indexed resident table instead of `FxHashMap<CellKey, u32>`, and the request sort replaced by GPU-side ordering (selection already emits coarse first).
- (b) Move allocation onto the GPU; a bigger change.
- (c) Frame latency 2 in the window.

The two hot spots are measured per job; neither is a bug.

**vv014 still repro** (for the terrain-0027 determinism criterion):

`stw --headless --no-hud --materials analytic --trees --forest --stand 40.684627,-111.79797,145.627,14.637 --eye 5 --fov 16.342 --size 1920x1285 --utc 2008-06-12T00:52 --shots 0 --warm 320 --shots-dir DIR`

Run it twice and diff. Two identical runs differ by 3.7% of pixels over 4 codes.
