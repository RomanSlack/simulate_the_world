---
id: ecology-0005
layer: ecology
title: stw-ecology crate, community fields with terrain-conditioned downscaling of BpS
status: claimed
owner: claude-agent-eco2
branch: ecology/0005-community-field
claimed_at: 2026-12-11
depends: [ecology-0003, terrain-0005]
metric: ecology/bps_agreement_30m
---

## Goal

Create the `stw-ecology` crate (CPU reference plus Slang) with `community_at`, `stratum_cover`, `class_density_q16` and the area-weighted pyramid, downscaling the 30 m BpS map to level 21 with a model on lidar-derived predictors.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Community state and placement" points 1, 2 and 5; Outputs.
- Predictors: aspect-driven insolation, topographic wetness from the un-humaned DEM, relative elevation, SSURGO depth and available water, climate water balance (Stephenson 1998).
- All page data and interpolation are integer (Q16), so CPU and GPU agree bit for bit.

## Acceptance criteria

- `ecology/bps_agreement_30m` >= 90% over the AOI (dominant community aggregated to 30 m vs BpS), scored on held-out tiles not used in training.
- Pyramid test: every coarser level equals the area-weighted mean of its children (rounding rule stated).
- CPU vs GPU: 0 mismatches over 10^6 random points at levels 18 to 24.
- Gallery: community boundaries over one 2 km area, 30 m vs downscaled, on a hillshade.
- Crate added to the workspace; build, tests and clippy clean.
- No em-dashes.
