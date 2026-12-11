---
id: core-coords-0003
layer: core-coords
title: Bench: precision during lateral flight across thousands of anchors
status: review
owner: claude-agent-geo2
branch: worktree-agent-a75c495ce70e7afd3
claimed_at: 2026-12-10
depends: [core-coords-0002, planet-shape-0003]
metric: core-coords/precision_px_max_lateral
---

## Goal

Measure precision and anchor seams in the case S0 never tested: lateral flight at 447 m/s, 100 m above an ellipsoidal surface, crossing at least 10^4 node anchors, with CPU-computed offsets.

## Context

Spec: [layers/core-coords/README.md](../../layers/core-coords/README.md). S1 flew this way on a flat plane with per-node CPU anchors but never measured precision or seams.

## Acceptance criteria

- New bench scene `coords-lateral-447`: 60 s of flight, anchors at cluster centres on the ellipsoid (from `planet-shape`), at least 10^4 distinct anchors used.
- Reports max error in px of all rendered sample points against f64 truth, and max on-screen distance between the same shared edge vertex drawn from two neighbouring anchors.
- `core-coords/precision_px_max_lateral` <= 0.01 px for both numbers, or a written explanation of the failure and a proposed fix.
- Result and numbers appended to the day's journal.

## Notes

Synchronous readback distorts GPU timing (S0 caveat); this task measures precision only, so that is acceptable.
