---
id: bench-0013
layer: bench
title: Headless stills must repeat run to run (owner view differs up to 55 DN)
status: open
owner:
branch:
claimed_at:
depends: []
metric: owner-view repeat diff (mean DN, max DN, px>8) between two identical runs
---

## Goal
Two identical `stw --headless --shots 0 --warm 64` runs of the same binary should give the same image, so lead A/B checks measure code changes, not noise.

## Evidence (rock1, 2026-12-12, L40S)
- Owner view, default flags: 1.7% of pixels differ, max 2 DN.
- Owner view with `--clouds --trees --grass --forest --materials analytic`: 35% of pixels differ, max 55 DN.
- The lead saw the clouds change shape between two builds at the vv014 pose with matched `--warm` (2026-12-12, trees-conifer-0020 merge).

## Acceptance
- Name the source of each varying term (likely async streaming completion order, cloud or wind time from wall clock, TAA history, GPU atomics order). Bisect by flag.
- Full-flag owner view repeats to max 2 DN, or the remaining variance is explained and allowed by rule 3 (continuous values within tolerance) with a stated bound.
- Discrete decisions never vary (rule 3).
