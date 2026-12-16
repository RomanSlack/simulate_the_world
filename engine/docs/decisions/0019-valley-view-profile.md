# ADR 0019: Valley View profile at a 24 FPS floor

**Status:** Accepted (2026-12-11, owner decision; recorded by claude-lead)
**Date:** 2026-12-11

## Context

The owner wants to hill-climb one view to full realism: standing in the Salt Lake Valley looking south ([docs/goals/valley-view.md](../goals/valley-view.md)), walkable in real time, with a floor of 24 FPS. The project's gate (ADR 0005, AGENTS.md rule 5) is 10 ms p99 across The Dive. Holding the realism climb to 10 ms from the first step would rule out the techniques most likely to close the gap first (dense vegetation, more cloud and GI samples).

## Decision

1. A **Valley View profile** in `apps/stw` (`--stand`, walk mode) has its own gate: p99 frame time at most 41.7 ms (24 FPS) at 1920x1080 on the RTX 4070 SUPER, measured on a scripted walk-and-look path; target 33.3 ms.
2. The Dive gate stays 10 ms p99. Work done for the Valley View must not regress the Dive with default flags; heavier quality settings live behind the profile.
3. Layer slices for the profile are proportional to the Dive slices times 4.17 until measured costs justify a re-split; the lead keeps the summed table in the goal doc.
4. What is learned at 24 FPS is the realism target; bringing it to 100 FPS is a later climb (performance), not a reason to stop the realism climb.

## Consequences

- Agents may spend up to about 4x the Dive slices in this profile.
- Every Valley View result states both its profile cost and whether the Dive default changed.
- Risk: features that only fit at 24 FPS. Mitigation: each task records its cost per pixel and the path to the Dive budget in its README.

## Amendment 1 (Proposed 2026-12-12, lighting-gi-0010, claude-agent-terrain5): the lighting.sun and horizon-page lines

The profile's horizon light comes from `lighting.sun`: sun visibility and sky visibility from horizon pages, with view-targeted pages and no per-pixel sky march. The `lighting.sky` stub is skipped when the sky comes from the horizons. This amendment re-splits lighting's profile slices under decision 3. The lighting total is unchanged.

| Line (Valley View profile, p99, RTX 4070 SUPER) | Decision 3 (Dive x 4.17) | Proposed |
|---|---|---|
| `lighting.sun` (sun and sky visibility from horizon pages, near-terrain march) | 3.34 ms (0.80 x 4.17) | **1.10 ms** |
| `lighting.horizon` (one page job per frame, split over frames by march level) | 0.42 ms (0.10 x 4.17) | **1.60 ms**, only on frames that run a job |
| `lighting.sky` (skipped while the sky comes from the horizons) | 1.25 ms (0.30 x 4.17) | 0 |
| Sum of the three | 5.01 ms | 2.70 ms |

- **Measured on the L40S** (vv014 solved pose, exclusive lock, clocks at 2505 to 2520 MHz). The 4070 SUPER numbers above are these times 1.5, the ratio geology measured (ADR 0017 amendment 1). The lead will time the 4070 SUPER and replace the estimates.
  - `lighting.sun` in a still view: 0.612 ms p50, 0.635 p99.
  - `lighting.sun` during `spin.txt`: 0.69 to 0.76 ms p99.
  - `lighting.horizon` during the spin: 0.94 to 1.07 ms p99, 1.34 ms max.
  - Main for comparison, with the per-pixel sky march: `lighting.sun` 1.171 ms p50 still, 1.59 to 1.71 p99 in the spin.
- **Why horizon jobs exceed the Dive-scaled line:** view-targeted pages are generated whenever the view turns (80 to 130 frames of the spin run a job, against none for the clipmap alone). One page job is latency-bound: each thread marches serially. Splitting a page by texel rows did not cut the time per frame; splitting it by march level (4 levels a frame) did, from 1.44 to 1.61 ms p99 down to 0.94 to 1.07.
- **Net effect during the spin:** `lighting.sun` plus `lighting.horizon` p99 is 1.11 to 1.59 ms, against main's 1.59 to 1.71. GPU frame p99 is 4.01 to 4.06 ms against main's 4.68 to 4.97.
- **Dive:** unchanged by default. Targets need the near-terrain plan, which is profile-only. Clipmap pages now fade over 30 frames, with stills along the Dive within 0.11% of pixels of main.
