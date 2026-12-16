---
id: ecology-0008
layer: ecology
title: Far-field land material, kernel BRDF derived from near-field statistics, scored against MODIS NBAR
status: open
owner:
branch:
claimed_at:
depends: [ecology-0004, ecology-0006]
metric: ecology/reflectance_err
---

## Goal

Implement the B0 to B2 far-field land material: RossThick-LiSparse coefficients per community state (R, G, B plus an NIR validation channel), first from an analytic geometric-optical placeholder (Li-Strahler type, leaf and soil reflectance from splib07 and PROSPECT), later from renders of placed instances as the plant layers come online. Stratum-set variants for handoffs; area-weighted pyramid; the `ecology-ortho` and `ecology-zoom` bench scenes.

## Context

- [layers/ecology/README.md](../../layers/ecology/README.md), "Statistics flow" rules 5 to 7, "Land surface colour from orbit", "Validation against measured reflectance".
- Never fit coefficients to satellite data. Satellite data judges the inputs (cover, component reflectance) through the derived far field.

## Acceptance criteria

- `ecology/reflectance_err` measured on public and held-out sets and logged against the `ecology-0004` baselines; target <= 0.02 absolute or 10% relative per channel, NDVI within 0.05 (report honestly if not met, with the present-analog bias in mind).
- `ecology/handoff_luma_step` measured on `ecology-zoom` for the tree switch at B2 (target <= 0.5 levels).
- `perf/ecology_ms_p99` (material) <= 0.30 ms on `dive-orbit-to-grass` B1 to B2 frames, through `tools/gpu-lock`.
- Gallery: engine orthographic render and a difference chart against the reference statistics (the satellite reference itself stays in `bench/references/`).
- No em-dashes.
