---
id: s14b-shrub-l2-hotspot-and-cost
layer: spikes
title: S14b, shrubland L2 aggregate crown with hotspot, and cost at 50 to 300 m
status: claimed
owner: claude-agent-shrub2
branch: spikes/s14b-shrub
claimed_at: 2026-12-11
depends: [s14-shrubland]
metric: spikes/s14_handoff_luma_err
---

## Goal

Make the shrubland L2 level (aggregate crown) correct and affordable, so the 50 m and 300 m bands pass.

## Context (S14 result, 2026-12-11)

- Near levels (0.3 m, 5 m) within 0.31 luma levels of brute force: pass. Far field L3 (baked from full-geometry tiles) passes for sagebrush (1.2% / 5.4%), fails for oak (4.1% / 14%).
- L2 has no hotspot (oak hotspot 71 to 96% low); the L1 to L2 step is +3.6 levels; 50 m +1.55 / +0.69 (L2 region +11.9 / +4.7) and 300 m +4.84 / +0.64 fail the 0.5 gate.
- Dropping L2 fixes accuracy but costs 6x at 300 m. Primary p99 at 50 m is 20 ms, 300 m 5.7 ms (software tracer, upper bound).

## Acceptance criteria

1. L2 scattering derived from leaf clusters (gap-probability or clumped-foliage phase with a hotspot), not a smooth volume: oak hotspot within 10% of the L1 reference.
2. 50 m and 300 m bands within 0.5 mean 8-bit luma of brute force at side and hotspot sun.
3. Oak L3 tile goniometer within 3% / 8%.
4. Report primary p99 per band before/after; target at least 2x lower at 50 m and 300 m.

## Notes

Coordinate ideas with S12b (forest stand volume) and S13b (meadow handoff): the same hotspot-aware aggregate may serve all three.

## Status (2026-12-11): paused by the lead (machine overloaded)

WIP on branch `spikes/s14b-shrub`. Built: shadow paths through each L2 crown use the Kuusk-correlated gap probability with c(delta) measured on L1, plus a clump correction table M measured on L1 crowns (`src/corr.rs`, shader flags `S14_L2`, quick tables via `S14_MTAB=quick`). Quick goniometer, L2 vs L1: sage R mean 15.2% -> 2.7% with the hotspot within 1%; oak 13.9% -> 8.9%, hotspot R -2% / +13%, J -6% / +11% (was R -42%, J -74 / -86%). Every attempt is logged in `spikes/s14-shrubland/experiments.jsonl` (tags s14b-*).

**Next step:** (1) quick bands at 50 m and 300 m with `S14_MTAB=quick`; (2) find the sage coverage deficit at view 85 (0.717 vs 0.772, already in the S14 baseline); (3) the oak back-lit error (M was measured on isolated crowns; try per height class, or measure it in the clone); (4) full c and M tables; (5) cost: move the L1 to L2 switch closer once L2 passes, timing with `S14_EST=primary`; (6) for the oak L3 gate, an 89 deg view bin and interpolation aligned with the hotspot.
