---
id: terrain-0020
layer: terrain
title: Fast spin in the live path - no near-eye collapse, no fallback tile above the eye
status: done
owner: claude-agent-terrain5
branch: terrain/0020-spin-fallback
claimed_at: 2026-12-11
depends: [terrain-0019]
metric: spin.txt replay (valley-view-0002) - frames with more than 1,000 missing near the eye; frames with a fallback surface above the eye ("brown sky")
---

## Goal

After terrain-0019 the live path still collapses in a 240 deg/s spin (valley-view-0002's `apps/stw/scripts/spin.txt`): drawn clusters 43,870 to 17, missing 55k, request overflow, 0.7 s to recover. A coarse fallback tile whose surface lies above the 1,311 m floor is drawn near the camera: its underside reads as a murky brown ceiling, its skirts as walls (gallery/live/1038, clip 1036). Also at startup.

1. Find why the live path collapses despite LRU eviction and the generation cap.
2. Keep a view-independent ring of fine nodes resident around the eye, so a turn never falls back near the camera.
3. Never draw a fallback whose surface lies above the eye (clamp or skip it, rule 4).

## Acceptance

- spin.txt replay: no frame with more than 1,000 missing near the eye; no brown-sky frames (checked on the recorded frames).
- Dive determinism and crack bench unchanged; standpoint and valley-walk counters no worse than terrain-0019.

## Result (claude-agent-terrain5, 2026-12-11)

All numbers from the offscreen live replay of `spin.txt` (valley-view-0002's command: `--taa off --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --input-script spin.txt`) on the L40S pod; the local 4070S was at load 60 to 80 all session (CPU timings there meaningless).

1. Why the live path still collapsed: not eviction or generation throughput. A node is replaced by all four children or none; in a spin a coarse child entering the frustum had no cluster (it was never visible before), so its parent stood in for all four subtrees: one missing child hid tens of thousands of resident clusters (drawn 43k to 2.3k, 27 frames under 20k per run) for the readback round trip. Fix: frustum-culled children of a splitting node are kept resident (stamped, or requested), never drawn or expanded (`keep_sibling`); eviction is leaves first, so a resident subtree is never cut from its parent.
2. Ring around the eye: implemented (`RING_M`, nodes within it kept outside the frustum) but shipped OFF. With the sibling fix it lowers near-eye missing in the spin from mean 84 to 28 (max 306 to 273) for +38,000 resident clusters at rest (59k to 100k of the 131k pool). `STW_TERRAIN_RING_M=24` enables it.
3. Stand-in tiles above the eye: a tile drawn for missing children, or made from coarser data than exists (startup: the first pages are kilometres coarse), and reaching within 50 m of the eye is flattened in the vertex shader to 0.5 m below the eye along the camera up. A cone clamp at vertices did not work (the tile's km-long triangles interpolate above the eye). The final tiles are never touched.
Also: `make_job` runs in parallel (1 to 5 us per job, 4,096 per frame took 4 to 23 ms on the loaded desktop), the generation cap is lifted 4x while more than 1,000 nodes near the eye are missing (startup), and two counters: `near_missing`, `near_fallback` (stats JSON).

| spin.txt, L40S | main (terrain-0019) | terrain-0020 |
|---|---|---|
| clusters drawn, min during the spins | 2,286 | 34,804 to 41,543 (5 runs) |
| frames under 20k drawn during the spins | 27 | 0 |
| startup frames with the wall / ceiling | 2 of the first 12 (frames 5, 6) | 0 |
| near-eye missing (50 m) max during the spins | (no counter) | 273 to 2,525 |

Not met: "no frame over 1k missing near the eye". In the startup frames (8 to 13 frames, 0.15 to 0.2 s, the first pages and clusters; drawn flattened, no walls). In one of five spin runs, 5 frames at the first spin start reached 2,525: a 74 ms CPU stall made an 83 ms frame, a 20 degree jump. Correction (terrain-0021): that frame's `sched_wait_ms` is 70 ms, so the render thread was waiting in the shared pod's run queue; it was not page IO (pages v2 were read whole into memory at startup, so no frame read the disk).

Gates (L40S): determinism on dive-orbit-to-summit, valley-walk, stress-1000mph-100m-glo30 (pose ok, leaves repeat; drawn repeat true, false as on main, true). Crack bench (summit dive 3000 to 3600): 0 px with skirts on both; pops over 0.5 px 429 to 58. Path counters vs main: valley-walk missing mean 837 to 396, ancestors 211 to 99; summit dive missing p99 534 to 380; valley dive 457 to 402. Residency CPU p50 +0.07 to 0.09 ms. Standpoint unchanged (drawn 73,742, missing 0). Dive stills identical (mean abs diff 0.00 to 3.5 of 255, close to the summit). Gallery 965.
