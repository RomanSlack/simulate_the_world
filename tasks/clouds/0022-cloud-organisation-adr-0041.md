---
id: clouds-0022
layer: clouds
title: "ADR 0041 step 2: cloud organisation between the ERA5 grid and 8 km (coarse field, then orographic steering)"
status: claimed
owner: claude-agent-orbitclouds
branch: clouds/0022-organisation
claimed_at: 2026-12-12
depends: [clouds-0021]
metric: orbit scorecard (layers/clouds/tools/orbit): cell sizes, spectrum slope and block correlation vs MODIS at 1,000 and 300 km; clouds.cover_vs_source gates (MAE <= 0.03, max <= 0.10)
---

## Goal
Implement ADR 0041 (Accepted): (A) a zero-mean organisation field at 64/32/16 km that redistributes the ERA5 cover, then (C) orographic steering of it toward ranges, weighted by convective indicators. The snapshot cell cover stays calibrated.

## Steps
1. GPU prototype behind a knob (`STW_CLOUDS_ORG`, default off), measured on the scorecard.
2. If it pays: CPU reference (`density.rs`, `noise.rs`), calibration measuring through it (offsets and a sampled `cover_lod0` solve), cache `STWCAL2`, parity tests, recalibrate the snapshots in use.
3. Orographic term (C), measured the same way.

## Acceptance
- Scorecard cell-size and spectrum slopes and block r at 1,000 and 300 km move toward MODIS; cross-scale terms do not get worse.
- `clouds.cover_vs_source` gates still pass; CPU/GPU parity within the contract; owner view re-checked (clouds move by design: report, do not hide).
- Clouds budget unchanged within noise.

## Progress (2026-12-12)
- Step 1 done: GPU prototype measured (README log, experiments.jsonl). Stochastic organisation alone does not move placement or cell counts toward MODIS; kept off.
- Next: orographic term (C) from ETOPO 2022, then calibration (CPU mirror, sampled cover_lod0 solve, STWCAL2) for whatever combination the scorecard keeps.

