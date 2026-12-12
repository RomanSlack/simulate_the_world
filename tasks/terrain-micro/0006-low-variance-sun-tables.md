---
id: terrain-micro-0006
layer: terrain-micro
title: Lower-variance sun factors in the statistics tables
status: open
owner:
branch:
claimed_at:
depends: [terrain-micro-0005]
metric: tables_hold_on_fresh_samples (ignored since terrain-micro-0005) passing at 3% on 6+ fresh seeds
---

## Goal

Make the tables' sun factor estimates precise enough that `tables_hold_on_fresh_samples`
passes again at its 3% tolerance, and un-ignore it.

## Context

terrain-micro-0005 made grain shadows exact (the old 0.3-grain, 8-step march missed most
of them). The CPU twin `ground::sun_visibility` now marches 0.05-grain steps, so far more
of the ground is shadowed at low sun and each Monte Carlo estimate of the sun factor is
noisier: with `TABLE_SAMPLES` (4096) points, fresh seeds 4242, 777, 1, 2, 3, 99 differ
from the table by up to 4.6% (sun bin 2, level 6), against 3% before. The test is
`#[ignore]`d with a pointer to this task; the lead did not accept widening the tolerance.
Measured on 6 seeds: relative std about 1% per estimate at bin 2; 16384 samples and a
256 m or 1 km sample area did not clearly reduce it (6 seeds is too few to tell 1.0 from
0.8%), so first measure the variance properly (30+ seeds) before choosing a fix.

## Acceptance criteria

- `tables_hold_on_fresh_samples` un-ignored, 3% tolerance, passes on at least 6 fresh seeds.
- Table build time in the live app stays under 1 s on the reference machine (4 threads).
- Pop gate and consistency unchanged within noise.

## Notes

Candidates: stratified or low-discrepancy sample points; analytic integration of the
Lambert term per grain with visibility sampled separately (control variate: the old
unshadowed factor is known exactly); more samples only for the low-sun bins.
