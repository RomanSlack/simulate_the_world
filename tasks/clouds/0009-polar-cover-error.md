---
id: clouds-0009
layer: clouds
title: Fix polar cover_vs_source cell-max error (0.28 vs 0.10)
status: claimed
owner: claude-agent-polar
branch: clouds/0009-polar-cover
claimed_at: 2026-12-11
depends: [clouds-0005]
metric: clouds/cover_vs_source_max
---

## Goal

clouds-0005 passes cover_vs_source on average (0.001 vs 0.03) but fails the per-cell maximum: 0.28 vs 0.10, in 570 cells, all poleward of 70 degrees. Find the cause (suspects: lat/lon to cube-cell resampling where meridians converge, ERA5 grid pole rows, cell-area weighting) and fix it.

## Acceptance

- cover_vs_source max at most 0.10 over all cells, mean still at most 0.03.
- CPU/GPU density parity still within 1%.
- Root cause written in the layer README log.
