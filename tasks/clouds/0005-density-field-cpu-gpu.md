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
