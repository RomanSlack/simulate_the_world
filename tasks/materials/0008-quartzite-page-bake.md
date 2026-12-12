---
id: materials-0008
layer: materials
title: Bake the quartzite rock material into the ADR 0018 page cache
status: blocked
owner: claude-agent-rock1
branch: materials/0008-decoupled-octaves
claimed_at: 2026-12-12
depends: [geology-0001, materials-0009]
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
- 2026-12-12 (geology-0003): with the lidar fields (v18, v19), class 1 f rises from 0.42 to 0.60, so there are more rock pixels: `geology.rock_material` at the west-face stand is 0.282 ms (L40S p50, shared lock), against 0.191 with v2. That is about 0.42 ms on the 4070, twice the 0.20 line. vv014 is unchanged (0.127).
- The rest mosaic of ADR 0025 decision 8 (shrub, grass and soil patches over the rest of rock cells) should be baked on the same path. The in-pass prototype (`STW_REST=1`) costs +0.016 ms and has straight lattice edges near. In the bake it needs several warp octaves (fractal patch edges) and within-patch detail, and must keep its mean of 1 per cell.
- 2026-12-12 (claude-agent-rock1, lead decision 2): claimed. `--rock` is opt-in, so its material cost (about 0.42 ms on the 4070 at the west stand on the lidar fields) is not a regression of the default Dive in the meantime.
- 2026-12-12: decoupled octaves (lead-approved alternative to the page cache) tried and reverted (branch materials/0008-decoupled-octaves, 3ca74a3 and its revert). Octaves spanning 8 to 16 or 16 to 32 px went to a half-resolution pass, reconstructed per pixel by a gradient step. Both lost on the L40S: west 0.326 and 0.332 ms against 0.309, vv014 0.182 and 0.166 against 0.145, because the cost sits in octaves spanning 2 to 8 px. Two driver findings: a gather written as an unrolled loop with `continue` hung the GPU, and a for loop over relief octaves in the new pass ran 4 to 5 ms (write both explicitly). Rows in `layers/materials/experiments.jsonl`. Blocked on the spike materials-0009 (map-view bake with history-free residency, and the cheaper-hash alternative).
