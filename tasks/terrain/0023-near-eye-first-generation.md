---
id: terrain-0023
layer: terrain
title: Near-eye-first cluster generation with a per-frame budget
status: review
owner: claude-agent-terrain5
branch: terrain/0023-near-first-gen
claimed_at: 2026-12-11
depends: [terrain-0021]
metric: spin.txt replay (valley-view-0002), 5 warm runs, --no-near-shadows - frames over 1,000 missing near the eye after startup; terrain residency CPU p99
---

## Goal

At each spin start the generation loop makes up to 8,192 clusters in one frame (residency 8 to 15 ms), coarse first, and the ground at the eye still misses (0 to 3 frames over 1k per run, terrain-0021). Generate the clusters nearest the eye and inside the frustum first, spread the rest over frames within a budget of about 2 ms, and let the resident coarser parent stand in meanwhile (safe since terrain-0020).

## Acceptance

- spin.txt, 5 warm runs, `--no-near-shadows` (until lighting-gi's `plan_near` worker lands): no frame after startup with more than 1,000 missing near the eye.
- Terrain residency CPU p99 under 3 ms on the same runs.
- Determinism and crack bench gates as main; dive stills unchanged.

## Notes

- Lead, 2026-12-11: near-eye-first with a ~2 ms time budget.

## Result (L40S, spin.txt, pages v4 warm, `--no-near-shadows` until lighting-gi's `plan_near` worker lands)

- New stats `res_parts` split terrain residency per frame. The spin's residency spikes were eviction, not generation: 16k to 19k slots were evicted in one frame after a whole-pool scan and select (4 to 6 ms).
- Kept: eviction spread over frames.
  - At most twice the last frame's allocations per frame; everything needed when free slots fall below FREE_LOW / 4.
  - Oldest first within 16,384-slot windows of a clock hand, at most 2 windows per frame.
  - Same age guard (EVICT_AGE) and leaves-first rule. LRU becomes approximate.
- Acceptance "residency p99 under 3 ms": not met.
  - p99 after startup: 3.32 to 3.79 ms over 7 clean runs (terrain-0021: 3.37 to 5.90).
  - Worst frame: 3.9 to 10.3 ms (was 4.8 to 14.6).
  - More frames sit just over 3 ms: 18 to 41 per run (was 19 to 27). The spin needs about 3,500 new clusters per frame, at about 1 us each on the render thread.
- Acceptance "no frame over 1k near-eye missing in 5 warm runs": not met strictly.
  - Final build: 0, 0, 1 (1,042) and 1 (1,244) frames.
  - A fifth run had 15 frames, with the GPU shared by another agent's run (gpu p50 6.0 vs 1.7 ms). It is discarded.
  - An earlier build with the same eviction gave 0, 0, 0. terrain-0021 gave 1, 0, 3, 2, 0.
- Measured and reverted:
  - Near-eye-first order: no measurable change. Near-eye missing averaged 88 per spin frame either way; the per-run max was higher (739 to 772 vs 508).
  - A 2, 2.5 or 3 ms time budget: 38 to 68 frames over 1k per run at 2 to 2.5 ms. The cap falls below the spin's demand, and the 4x near-gap lift then makes the next frames longer.
  - Fixed caps of 2,048 or 3,072 without the lift: 143 or 25 frames over 1k.
- Gates:
  - Determinism as main: pose ok and leaves repeat on summit, valley-walk and stress; drawn repeat is false on valley-walk, as before.
  - Dive stills vs terrain-0021: mean abs diff 0 to 0.54.
  - Path counters within noise (valley dive missing mean 127 to 64).
  - Crack bench not run (no geometry or morph change).
- Next, for 3 ms: take job setup and allocation bookkeeping off the render thread (one frame of latency), or allocate on the GPU.
