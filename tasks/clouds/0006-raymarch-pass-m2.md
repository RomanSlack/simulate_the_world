---
id: clouds-0006
layer: clouds
title: "Cloud ray-march passes in the frame graph (M2 placeholder)"
status: claimed
owner: claude-agent-clouds3
branch: clouds/0006-raymarch-m2
claimed_at: 2026-12-11
depends: [spikes-s9, clouds-0005, render-core-0003, atmosphere-0005]
metric: pass.clouds
---

## Goal

Register `clouds.march`, `clouds.reconstruct` and `clouds.composite` in render-core's frame graph, so clouds appear in The Dive from orbit to the ground within budget. The passes use:
- half-resolution marching;
- temporal accumulation;
- a near segment marched without reuse;
- aerial perspective from `atmosphere`.

## Context

See the spec's Lighting and Fly-through sections, and use S9's measured configuration plus any fallback it chose. Use the default phase function and default Wrenninge octaves until clouds-0008 fits them.

## Acceptance criteria

- **Budget:** `pass.clouds` p99 <= 1.5 ms on `dive-orbit-to-valley` (camera above 1 km) and <= 0.6 ms on `stress-1000mph-100m`, or the per-band lines adopted after the spec's open question 1. Measure through `tools/gpu-lock` with clocks recorded.
- **Temporal quality:** report `clouds.temporal_err` on `clouds-flythrough` (or on S9's path until bench adopts it).
- **Robustness:**
  - no NaN or Inf pixels anywhere on the paths (checked per frame);
  - history resets at path start, and the image hash is the same from run to run on one machine.
- **Composite order verified:** clouds draw over terrain and sky, rays stop at `vis.depth`, and the cloud-terrain intersection on Twin Peaks shows no seam.
- **Gallery:** orbit, in-cloud and ground frames.
- No em-dashes.
