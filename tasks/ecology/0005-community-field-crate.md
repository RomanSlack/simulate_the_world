---
id: ecology-0005
layer: ecology
title: stw-ecology crate, community fields with terrain-conditioned downscaling of BpS
status: review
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

## Status (2026-12-11, claude-agent-eco2): review

- `ecology/bps_agreement_30m`: **99.74%** on held-out 100 x 100 px tiles (30%, sha256-chosen; 1.07 M pixels). Pass.
- Pyramid: over the whole AOI, all 57.0 M cover cells of levels 12 to 20 equal the area-weighted mean of their children rounded half up (f64; within 1e-9 of an exact half either neighbour is accepted), max error 0.500 Q16, 0 rule and 0 validity mismatches; coarse states equal the top-two leaf area fractions, ties to the lower id (1,109 sampled cells, 0 mismatches). Pass.
- CPU vs GPU: 10^6 random points at levels 18 to 24 on the L40S, 0 state and 0 cover mismatches on the built Dive field and on a synthetic field. Pass.
- Gallery: `gallery/2026-12-11/850-ecology-community-field-2km.webp`. Pass.
- Crate `stw-ecology` in the workspace; build, `cargo clippy -p stw-ecology --all-targets -- -D warnings` and `cargo test -p stw-ecology` clean on the pod. Pass.
- Deviations: `class_density_q16` not built (ADR 0012 replaced it with `class_t24`, which needs `ecology-0006`'s crown-area inversion). Predictors used: elevation, heat load, TPI 50 m and 300 m, TWI; SSURGO depth and climate water balance not used. Terrain conditioning showed no measurable skill in the 90 m to 30 m transfer test (best terrain config ties smoothing within 0.02 pp), so sub-30 m edges are smoothed BpS, not terrain-following; follow-up in the ecology README, Open question 10. `stratum_cover` returns `Option` (None without data) and uses a placeholder cover table.
