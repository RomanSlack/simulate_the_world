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
