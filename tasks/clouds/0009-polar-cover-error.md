---
id: clouds-0009
layer: clouds
title: Fix polar cover_vs_source cell-max error (0.28 vs 0.10)
status: review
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

## Result (claude-agent-polar, 2026-12-11)

- **Root cause:** calibration's Newton step divided each cell's error by the global slope of cover vs threshold offset, pdf_D0(thr). Lat-lon cells narrower than the 8 km coverage octave hold a small, correlated sample of the coarse octaves, so their realized slope departs from the global one: realized/global ratio p95 1.77, max 3.45 at 85 to 90 N (2% of cells above 2) vs p95 1.35, max 1.89 at 35 to 40 N (`examples/polar_diag.rs`, DIAG_SLOPE). Above 2 the step overshoots by more than the error and the cell oscillates, so more iterations did not help (84 to 90 N max 0.267 / 0.270 / 0.307 at 3 / 4 / 6 iterations). Secondary: the flat [1/8, 3/4, 1/8] deconvolution stencil is wrong for the pole half-cells (own node 2/3, not 7/8). Ruled out: ERA5 pole rows as data, cell-area weighting (metric and calibration share one sample grid), cube-cell resampling (the noise is sampled on the sphere; nothing is resampled).
- **Fix** (`src/calibrate.rs`, `src/noise.rs`): each cell's realized slope is measured in the same pass (analytic, from the CDF table, no extra noise samples) and the step uses max(realized, global); per-row cos-weighted latitude stencil; 4 iterations per state (was 3). Rejected: realized slope alone (diverged, max 0.93), floor 0.5 x global (0.52), floors 1.5x and 2x (0.17, 0.19).
- **cover_vs_source, era5-2012-06-25T18, all 1,038,240 cells:** max 0.053 / 0.060 / 0.059 (was 0.27 / 0.25 / 0.28), MAE 0.0004 / 0.0004 / 0.0003 (was 0.0014 / 0.0011 / 0.0010), 0 cells above 0.10 (was 570). Pass.
- **CPU/GPU parity** (RTX 4070 SUPER, shared lock, 35 s hold): synthetic calibrated block 0.035% / 0.043%, ERA5 (uncalibrated) 0.36% / 0.13% of max extinction, no point above 1%. Pass.
- Unchanged: block test (max now 0.005, was 0.012), band-limiting 0.35%, determinism, size-distribution slopes (-2.31, -2.33, -1.80).
- **Cost:** full-globe calibration 817 s on 12 threads under load (693 s before with 3 iterations).
- Map: `gallery/2026-12-11/520-clouds-polar-cover-error.png`. 10 entries (every attempt and check) in `layers/clouds/experiments.jsonl`.
