---
id: materials-0008
layer: materials
title: Bake the quartzite rock material into the ADR 0018 page cache
status: claimed
owner: claude-agent-rock1
branch: materials/0008-decoupled-octaves
claimed_at: 2026-12-12
depends: [geology-0001]
metric: geology.material GPU ms p99 (Valley View profile and the west-face stand)
---

## Goal

Move `quartzite_eval` (the rock material of ADR 0025 decision 5, run per pixel per frame by geology's pass `geology.rock_material`) into the procedural virtual texture cache of ADR 0018. Rock faces are static, so each page is baked once and then looked up. Withdraw or reduce the interim 0.20 ms line of ADR 0017 amendment 1.

## Context

- Measured cost (geology-0001, 2026-12-12, L40S p50, shared lock, not timing runs; the 4070 SUPER is about 1.5x slower on this code, per the lead's measurement):
  - vv014: `geology.rock_material` 0.123 ms;
  - west-face stand: 0.191 ms.
- Per term at vv014 before the cuts: joints 0.051, varnish 0.036, cracks 0.024, lichen 0.017, grain up to 0.048 when close.
- About 9 to 11 gradient noises per rock pixel remain after deriving three masks from other calls' derivatives (`quartzite_derivative_masks`).
- The material's inputs are planet-fixed (lattice point, joint and bed phases from a regional attitude, the drip and streak lattices along the local vertical). They are a pure function of position, apart from:
  - the sun-dependent crack-slot darkening `qz_crack_dark`;
  - the stair compensation `qz_stair_comp`, which uses the current sun and sky weights.
  Those two must stay per pixel, or be baked as sun-independent terms (for example slot depth and stair share) and lit at lookup.
- Footprint fades are by mip level in the cache (ADR 0010). The cache's coarser mips must keep the mean, which the material already guarantees per term.

## Acceptance criteria

- `geology.material` p99 at most 0.10 ms on the 4070 SUPER in the Valley View profile, and at most 0.20 ms at the west-face stand, both with a warm cache.
- The bake fits in the ADR 0018 bake budget at the Dive's camera speeds.
- vv014 and the west-face stand match the per-pixel material:
  - mean within 0.5 DN;
  - band powers within 5% (`layers/geology/tools/vv014_spectrum.py`);
  - no pop or shimmer on the stand fly path.
- The term switches (`STW_QZ_OFF`) still work, and so does geology's `qz_niche` (ADR 0029, shares `qz_crack_terms`).

## Notes

- Lead decision 2026-12-12: no content cuts; the bake is the real fix for the rock material's cost.
- Geology owns the material function's call site and contract (ADR 0025 decision 5); materials owns the cache.
