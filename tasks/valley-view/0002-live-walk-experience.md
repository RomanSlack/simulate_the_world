---
id: valley-view-0002
layer: valley-view
title: "Live walk feels like a good game: smooth first-person movement, no visual breakage while moving"
status: review
owner: claude-agent-live1
branch: valley-view/0002-live-walk-experience
claimed_at: 2026-12-11
depends: [valley-view-0001]
metric: windowed CPU and GPU frame p99 while walking and turning (target <= 33 ms, hitches > 50 ms: 0); visual defect count in recorded live walks (holes, black, LOD popping, lighting flicker): 0
---

## Goal

The owner ran the live window (`stw --clouds --trees --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00`, 4070 SUPER, desktop loaded) and reported:
- Visuals: "holes/black/garbage, flickering/popping, lighting was messed up, terrain LOD going in and out". A scripted headless walk on the same flags looked clean, so this is specific to the windowed/interactive path.
- Movement: "felt terrible, I couldn't speed up and I was stuck; copy a video game's method".
- Session stats: frames 1,733, CPU frame p50 13.8 ms p99 120 ms; terrain CPU p99 60.9 ms, max 176 ms; GPU p99 23.2 ms (clouds group p99 18.7 ms).

## Work

1. Reproduce what the owner sees without a human: an input-script mode (recorded keys and mouse deltas replayed through the real windowed controller and the non-deterministic live code paths, not the bench path) that records video, so every fix is checked on the same input.
2. Visual breakage while moving: find each cause (windowed residency/streaming, readback ring skips, TAAU history on fast turns, trees/grass non-deterministic mode, sky SH readback) and fix it at the right layer (via the lead for other layers).
3. Movement: a standard first-person controller as in good games (e.g. Quake/Source-style ground acceleration and friction, sprint, smooth mouse look with raw input and sensible sensitivity, jump optional, step-up over small terrain bumps, no getting stuck on terrain), speeds from human data (walk 1.4 m/s, jog 3 to 4, sprint 6 to 7), plus a fast fly mode. Keep the code in apps/stw.
4. Hitches: windowed frame p99 within the 41.7 ms profile gate (ADR 0019), target 33 ms.

## Acceptance

- Before/after videos of the same scripted walk-and-look in the gallery; frame time charts.
- The owner tries it live and confirms.

## Status (2026-12-11, claude-agent-live1)

Done on the branch: input-script replay (window or `--headless`, same live paths) with constant-rate recording; TAA (ADR 0024 Proposed, on in the live `--stand` profile); first-person controller and fly mode; Esc frees the mouse and Esc Esc quits; per-part engine CPU timings in `--stats`. Gallery 1030 to 1035.

Open, owned elsewhere: fast-turn holes (terrain pool collapse, terrain-0019 and eviction of drawn ancestors); grass anchor rebuild spikes of 21 to 31 ms on the render thread (grass, routed via the lead); windowed present stalls (not reproducible offscreen; owner can try `--present fifo-relaxed`); cloud hole and brown sky after fast turns (re-check after terrain-0019). The owner has not tried the new controller live: acceptance item 2 is pending.
