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
