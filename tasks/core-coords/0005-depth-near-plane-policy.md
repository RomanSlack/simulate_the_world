---
id: core-coords-0005
layer: core-coords
title: Reversed-Z near-plane policy and depth-pair test
status: claimed
owner: claude-agent-geo
branch: worktree-agent-a6bd2ba4c6d432636
claimed_at: 2026-12-10
depends: [core-coords-0002]
metric: core-coords/zfight_rel_sep
---

## Goal

Implement `near_plane(d_nearest)` (5% of distance, clamped to [1e-7 m, 50 m]) and quantify depth resolution at every decade, replacing S0's visual 'no z-fighting' with a number.

## Context

Spec: [layers/core-coords/README.md](../../layers/core-coords/README.md). (Precision model, point 6).

## Acceptance criteria

- New scene `coords-depth-pairs`: two parallel surfaces at relative separations 10^-3, 10^-4, 10^-5, 10^-6 of camera distance, at each decade from 10^7 m to 10^-5 m.
- Reports the smallest relative separation that renders without any pixel of the farther surface winning.
- `core-coords/zfight_rel_sep`: 10^-5 x distance resolved at every decade, or the failing decades listed with a proposed fix.
- Depth format, compare function and projection match research 01 section 6 (Depth32Float, Greater, infinite far).

## Notes

`d_nearest` is a plain input here; who publishes it at B4 and B5 is an open question in the spec.
