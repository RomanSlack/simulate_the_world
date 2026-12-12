---
id: clouds-0021
layer: clouds
title: Orbit-to-ground cloud far field (B0 to B2) and the orbit-cloud scorecard
status: review
owner: claude-agent-orbitclouds
branch: clouds/0021-orbit-far-field
claimed_at: 2026-12-12
depends: []
metric: orbit-cloud scorecard (layers/clouds/tools/orbit/score.py): cloud fraction, cell-size spectrum, brightness distribution, edge sharpness vs MODIS; cross-scale mask consistency
---

## Goal
Owner request 2026-12-12: the clouds seen from orbit look wrong (time-slider-0001 audit, gallery 1433 and 1434: a smeared veil from about 1,100 to 300 km, flat grey blobs below 60 km, stair-step blocks at sunset). Make the far-field cloud representation (B0 to B2) match satellite imagery at each altitude, and guarantee that every altitude shows the same field.

## Steps
1. Research note `docs/research/clouds-orbit-to-ground.md`: how the leading systems render orbit-to-ground clouds, and what real cloud fields look like from orbit (statistics per altitude).
2. Scorecard: nadir live-engine stills at 1,000, 300, 60 and 10 km and from the ground over a fixed spot and time, compared with MODIS (evaluation only, `$STW_DATA/refs/clouds/orbit`). Metrics: cloud fraction agreement, cell-size spectrum, brightness distribution, edge sharpness, and cross-scale mask consistency (masks from each altitude reprojected to the ground).
3. Climb one measured change at a time, inside the clouds budget; ADR first if a contract or the shared field definition changes (coordinate with clouds-0016 through the lead).

## Acceptance
- Research note and scorecard committed; baseline measured.
- Each change logged in `experiments.jsonl` with before and after scores; gallery shows orbit, 300 km, 60 km, 10 km and ground views of the same spot and time.
- Near-field profiles (Valley View, owner view) unchanged unless intended.

## Notes
- File boundary (lead, 2026-12-12): clouds-0016 owns src/shadow.rs, shaders/shadow.slang, tools/above/shadow_*.sh and small edits in pass.rs, lib.rs, build.rs, clouds_bench.rs. Signatures of cl_column, cl_col_layer, cl_layer_sigma, cl_height, cl_dcov and the layer layout change only after agreement through the lead.

## Progress (2026-12-12)
- Done: research note; scorecard (`layers/clouds/tools/orbit/`); Dive-date snapshots `era5-2026-10-01T22/T23`; step 1 (independent-column compositing plus slab multiple scattering, march.slang): see layers/clouds/README.md log and experiments.jsonl. ADR 0041 Accepted.
- Open: ADR 0041 decision and build (coarse octaves, orographic conditioning); the sunset deck vs GOES 01:00; soft edges at 60 and 10 km; a Rayleigh-fair scorecard channel.

