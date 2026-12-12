---
id: lighting-gi-0011
layer: lighting-gi
title: Near-terrain page planning without render-thread hitches
status: review
owner: claude-agent-rock1
branch: lighting-gi/0011-near-plan-async
claimed_at: 2026-12-12
depends: [lighting-gi-0010]
metric: spin.txt horizon.update (cpu_parts[1]) max ms
---

## Goal

lighting-gi-0010's `plan_near` cast its whole 32 x 20 CPU ray grid on the render thread every 15 frames: 45 to 47 ms on the L40S in `apps/stw/scripts/spin.txt` (terrain agent, 2026-12-11), a 3-frame jump in a turn and terrain near-eye misses afterwards (17 to 29 frames per run with near shadows, 1 to 3 without).

## Acceptance

- spin.txt replay (`--taa off --materials analytic --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00`), L40S: no `horizon.update` frame over 2 ms.
- Near-eye missing over 1,000 only at startup, as with `--no-near-shadows`.
- vv014 render unchanged within noise.

## Result (L40S, shared lock)

The plan is amortised over frames: 4 grid rays per frame on a 24 x 15 grid (a full plan every 90 frames, swapped in when complete), rays cut at 40 km (farther ground is the horizon pages' levels) with 5% steps, and data page uploads capped at 48 per frame (96 cost 2.0 to 2.4 ms at startup). Deterministic in frames, so headless runs repeat. A worker thread was not used: terrain's `PageStore` is owned by `stw_terrain` (not shareable without a terrain contract change), and the amortised plan already meets the gate.

| spin.txt | horizon.update max | p99 | p50 | frames > 2 ms | frames near-missing > 1k |
|---|---|---|---|---|---|
| main (terrain agent) | 45 to 47 | | 0.3 | every 15th | 17 to 29 |
| 16 rays/frame, 32 x 20, 80 km | 7.12 | 7.06 | 0.92 | 232 | |
| 4 rays/frame, 24 x 15, 40 km, uploads 64 | 2.00 | 1.52 | 0.33 | 1 | 8 (startup 3 to 10) + 2 |
| same, uploads 48 | **1.71** | 1.27 | 0.37 | **0** | **8 (startup 3 to 10 only)** |

vv014 (solved pose, photo time): mean absolute pixel difference to main 0.14 (of 255), against 2.1 for main with and without near shadows; scorecard identical within 0.1.
