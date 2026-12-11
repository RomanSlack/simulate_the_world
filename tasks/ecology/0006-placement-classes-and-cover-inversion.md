---
id: ecology-0006
layer: ecology
title: Placement classes on procgen-core placement, cover-density inversion, species and integer survival
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
depends: [ecology-0002, ecology-0005, procgen-core-0008]
metric: ecology/aggregate_cover_err
---

## Goal

Implement `instances(cell, class)` for `ecology.tree`, `ecology.shrub` and `ecology.clump` with integer survival, species from integer cumulative weights, tree-shrub-clump exclusion, target height and crown radius, and the cover-density inversion with a correction measured for procgen-core's jittered grid. Build realized-cover pages up to `L_real`.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Statistics flow" rules 2 to 4 and "Community state and placement" point 4.
- Boolean model: lambda = -ln(1 - C) / E[A]. Jittered grids overlap less than Poisson, so measure the correction instead of assuming it.

## Acceptance criteria

- `ecology/aggregate_cover_err` <= 1 percentage point at and above `L_real` over 10^4 random cells (crowns rasterized at 10 cm); realized pages exact below `L_real`.
- Placed counts per cell consistent with the density field (chi-square, p > 0.01 over 10^4 cells).
- `ecology/placement_moves` = 0 on `procgen-placement-zoom`; `ecology/placement_hash_mismatch` = 0 CPU vs GPU over 10^6 candidates.
- `perf/ecology_ms_p99` (placement) measured on `stress-1000mph-100m` through `tools/gpu-lock` with clocks recorded; target <= 0.25 ms.
- No em-dashes.
