---
id: core-coords-0006
layer: core-coords
title: SimTime: integer microsecond ticks, time anchors, exact phases
status: review
owner: claude-agent-geo2
branch: worktree-agent-a75c495ce70e7afd3
claimed_at: 2026-12-10
depends: [core-coords-0002]
metric: core-coords/time_phase_err
---

## Goal

Implement `SimTime(i64)` (microseconds since J2000.0 TT), `as_jd_tt()`, `phase(period)`, the GPU `t_rel` with periodic rebasing, and a determinism test for long runs.

## Context

Spec: [layers/core-coords/README.md](../../layers/core-coords/README.md). (Precision model, point 7). Research 01 section 6 proposed f64 seconds; the spec argues for integer ticks.

## Acceptance criteria

- `phase()` error <= 10^-6 cycles after 30 days and after 18,000 years of simulated time, for periods from 0.01 s to 1 year.
- `t_rel` never exceeds one hour before rebasing; its f32 spacing stays <= 0.24 ms.
- A fixed-step loop of 10^6 steps produces a bit-identical state hash on two runs and on two machines (or CPU vs llvmpipe if only one machine is available).
- `core-coords/time_phase_err` reported in the scorecard.

## Notes

Conversion to UT1 and Earth rotation belong to `celestial`; only provide TT here.
