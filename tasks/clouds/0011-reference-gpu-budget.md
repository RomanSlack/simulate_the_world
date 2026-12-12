---
id: clouds-0011
layer: clouds
title: Clouds within budget on the RTX 4070 SUPER (turn --clouds on by default)
status: claimed
owner: claude-agent-clouds5
branch: clouds/0011-reference-gpu-budget
claimed_at: 2026-12-11
depends: [clouds-0010]
metric: pass.clouds p99 on the 4070 SUPER, dive-orbit-to-valley-wgs84 (above 1 km <= 1.5 ms, at or below <= 0.6 ms)
---

## Goal

clouds-0010 met budget on the L40S (1.14 / 0.52 ms) but the reference 4070 SUPER measures 2.95 / 2.76 ms. Near the ground the far-segment march alone is 1.70 ms. Ideas from 0010: fewer far steps when the camera is below the cloud base and history has converged; 1-in-4 far update above the deck (temporal_err on cloud pixels was 0.090 with it, over 0.08); a half or quarter resolution far march with depth-aware upsample. Also VRAM: 108 MB vs 96 MB (8-bit columns or clipmap).

## Acceptance

- 4070 SUPER p99 within both budgets (exclusive lock, clocks logged), L40S still within; temporal_err p95 <= 0.08 overall and on cloud pixels; no NaN; determinism as in 0006.
- Live-app stills along the whole Dive with clouds on, orbit_shots_check passes; then flip `--clouds` on by default.
