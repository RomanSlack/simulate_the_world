---
id: shrubs-0003
layer: shrubs
title: Prefiltered thicket material below 2 px per clump (L3)
status: open
owner:
branch:
claimed_at:
depends: [shrubs-0002]
metric: shrubs/handoff_pop (L2 to L3), shrubs/cell_mean_err
---

## Goal

Below about 2 px per clump, replace the clumps with their prefiltered mean (cover, tone, self-shadow; S14b's L3 phase-angle table), blended by footprint, never swapped by hash. Pin the cell mean to terrain's albedo (rule 4).

## Acceptance criteria

- No step at the L2 to L3 transition on a 5 km to 300 m approach: resolved pop under 1e-3 (S14b's hashed swap: 2.8e-2), mean step under 0.5 levels.
- Cell mean within 2% of terrain's albedo at vv014 and the west-face stand.
