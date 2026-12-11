---
id: clouds-0005
layer: clouds
title: "Cloud density function: CPU reference and Slang, coverage-preserving downscaling"
status: review
owner: claude-agent-clouds2
branch: worktree-agent-a0b5dc605308f77f1
claimed_at: 2026-12-10
depends: [clouds-0001]
metric: clouds.cover_vs_source, clouds.size_distribution_slope, clouds.determinism
---

## Goal

Create the crate `stw-clouds` with:
- `CloudParams` and snapshot decoding;
- the CPU noise-volume generator;
- `cloud_column`;
- `cloud_density` (the f64 reference) and the matching Slang `cloud_density`.

## Context

See the spec's Decision 2, "The density function". Noise volumes are generated on the CPU from `procgen-core` seeds, using integer hashing and IEEE basic ops only, so they are bit-identical everywhere. They are sampled in ECEF, with per-octave offsets reduced on the CPU. Until clouds-0004 lands, use a synthetic snapshot generator (documented and deterministic).

## Acceptance criteria

- **`clouds.cover_vs_source`:** generated cloud fraction (CPU, 1 km sampling), aggregated per 0.25 deg cell, vs the snapshot's cover: mean absolute error <= 0.03 and max <= 0.10, for each layer.
- **`clouds.size_distribution_slope`:** measured on the generated field between 1 and 100 km. Report only: the target of -1.66 +/- 0.2 is what later work climbs toward, not a merge blocker for this task.
- **`clouds.determinism`:**
  - the CPU hash at 10^6 fixed points is the same on 1, 4 and 16 threads;
  - noise volume bytes are bit-identical across runs;
  - CPU vs GPU density differs by at most 1% of maximum extinction (the GPU check runs on the reference machine).
- **Zero-mean band-limiting** (the procgen-core rule): adding octaves by footprint changes the mean extinction over a coarse cell by <= 1%.
- Crate added to the workspace; `cargo test` and clippy clean. No em-dashes.

## Result (claude-agent-clouds2, 2026-12-11)

- **Crate `stw-clouds`** (`layers/clouds/`): `CloudParams`, `stw.clouds.snapshot/1` decoder (plus a documented synthetic snapshot), 128^3 x 4 u8 noise volume from integer hashing, `cloud_column`, f64 `cloud_density`, `calibrate` (per-snapshot coverage offsets), and `shaders/clouds.slang` with a SPIR-V freshness test. Coverage noise is 2D per column (S9's fix).
- **`clouds.cover_vs_source`, full globe, era5-2012-06-25T18** (`examples/cover_vs_source.rs`): uncalibrated MAE 0.037 / 0.028 / 0.022, max 0.61. Calibrated: MAE 0.0014 / 0.0011 / 0.0010 (pass); max 0.27 / 0.25 / 0.28 (**fail**). All 570 failing cell-layers are poleward of 70 deg (471 poleward of 85 deg), and no cell equatorward of 70 deg exceeds 0.10. The test gate (`tests/coverage.rs`, 196 cells around Salt Lake on the synthetic snapshot) passes with MAE <= 0.0005, max <= 0.012. Polar fix proposed in README Open question 11.
- **`clouds.size_distribution_slope`** (report only): -2.31 NE Pacific Sc, -2.32 Great Basin, -1.81 tropical W Pacific (target -1.66 +- 0.2).
- **`clouds.determinism`:** the hash of 10^6 points is 351c4875c3b2d1ad on 1, 4 and 16 threads, and the noise bytes are bit-identical. GPU vs CPU on the RTX 4070 SUPER (driver 580.178.04): max |GPU - CPU| is 0.037% and 0.046% of max extinction on the synthetic calibrated snapshot, and 0.36% and 0.13% on ERA5 T18 (200,000 points each, within 20 and 50 km of Twin Peaks, footprints 0 to 20 km); no point is above 1% (pass). On llvmpipe, 4 ERA5 points at footprints under 300 m reach 1.9%. The first GPU run hung the GPU (Xid 109): a `continue` in the shader's layer loop became an endless loop somewhere in Slang to SPIR-V to naga (step not isolated). Fixed with early returns in a helper function.
- **Band-limiting:** on a cell-aligned 1 x 1 deg box, the worst change in mean extinction is 0.35% (pass). A box that cuts snapshot cells sees 1.8% (reported only): the sub-cell realization differs by design.
- **Cost:** full-globe calibration takes 8 to 12 min on 12 CPU threads; where it should run is README Open question 10.
