---
id: terrain-micro-0004
layer: terrain-micro
title: Ground detail cost to 1.5 ms (grid traversal) and grazing-view brightness bias
status: claimed
owner: claude-agent-micro3
branch: terrain-micro/0004-traversal-view-tables
claimed_at: 2026-12-11
depends: [terrain-micro-0003]
metric: pass.terrain_micro p99 below 10 m on the 4070 SUPER (12.0 ms today, L40S 4.95) and block-mean luma bias at 1 to 12 m (+6.9 to +18 levels today)
---

## Goal

terrain-micro-0003 passed the pop gate (9.6e-7 vs 1e-4) and is in apps/stw behind `--micro`, but costs p99 4.95 ms on the L40S and 12.0 ms on the 4070 SUPER below 10 m (budget 1.5), latency bound on 11 to 70 grain lookups per pixel; and grazing views render 4 to 6% brighter than the base because the prefiltered tables are area averages, not averages over what view rays hit.

1. Cost: walk the grid cells the ray crosses and intersect each grain analytically instead of fixed steps; then half-resolution marching with depth-aware upsample if needed; the step cap of 8 (saves 1.2 ms under 0.1 m) once silhouettes are checked. If 1.5 ms is out of reach, measure the best and write the ADR 0017 amendment proposal.
2. Bias: view-angle-binned tables (visible-fraction weighted albedo and sun factor), so block-mean bias is under 2 levels from 56 m to 1 m.
3. Then flip `--micro` on by default if both budget and pop gate hold on the 4070 SUPER.

## Acceptance

- p99 per distance band on both GPUs; pop gate still under 1e-4; bias table; live-engine descent recording; orbit_shots_check passes; stills along the whole Dive unchanged above 100 m.
