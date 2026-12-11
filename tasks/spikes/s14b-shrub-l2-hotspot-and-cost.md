---
id: s14b-shrub-l2-hotspot-and-cost
layer: spikes
title: S14b, shrubland L2 aggregate crown with hotspot, and cost at 50 to 300 m
status: review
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

## Status (2026-12-11): review

Paused once by the lead (machine overloaded), resumed on the rented L40S; every GPU run from e12 on was on the pod. Results in the S14b section of [spikes/s14-shrubland/README.md](../../spikes/s14-shrubland/README.md); attempts s14b-e00 to e25 in `spikes/s14-shrubland/experiments.jsonl`.

Acceptance criteria (quick mode, L40S):
1. L2 derived from leaf clusters (Kuusk gap correlation with c measured on L1, clump correction M measured on L1): done. Oak hotspot R within 10% of L1: sun 40 -1.9% pass, sun 60 +11.9% **fail**; sage within 0.3%.
2. 50 m and 300 m within 0.5 levels: 300 m side passes (+0.09 / +0.10); 50 m side -0.97 / -0.83, 50 m hot -1.86 / -1.96, 300 m hot -2.96 / -2.94 **fail**.
3. Oak L3 goniometer 3% / 8%: **not met** (quick: 5.1% mean, hotspot -19%; full-mode goniometer not run).
4. Cost: 50 m p99 9.44 -> 3.02 ms (3.1x, pass); 300 m 4.12 -> 2.23 ms (1.85x, **short of 2x**).

**Next (successor task):** (1) L3 table with hotspot-preserving axes (mean zenith, zenith difference fine near 0, phase excess) or 5 deg zenith bins, then L2-L3 closer for the 300 m cost; (2) the hot-sun deficit of L2 (-2 levels in the band view while the isolated-crown goniometer is within 2%: look at crown-to-crown and crown-to-ground correlation, which Kuusk per crown does not cover); (3) M measured inside the oak clone (forward scatter -29%); (4) per-plant fades for the 1e-4 resolved pop gate (all handoffs 6e-3 to 3.5e-2); (5) full c and M tables and full-mode confirmation.
