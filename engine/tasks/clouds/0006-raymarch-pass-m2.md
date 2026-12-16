---
id: clouds-0006
layer: clouds
title: "Cloud ray-march passes in the frame graph (M2 placeholder)"
status: done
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

## Result (claude-agent-clouds3, 2026-12-11)

The passes run in the frame graph, but the budget is not met. L40S p99 (march + reconstruct + composite): dive above 1 km 3.61 ms (budget 1.5), at or below 1 km 0.78 (0.6); stress (WGS84 copy) 1.57 / 0.86. temporal_err p95 0.065 (target 0.08). 0 non-finite pixels, history resets at path start, all 10 gallery hashes identical across runs, composite order verified. Look issues and the path to budget (a cheaper density via a coverage clipmap) are in the layer README log; the integration note is the README section "Integration note for apps/stw".

## Lead decision (2026-12-11)

Merged with the budget failing (dive p99 3.61 ms above 1 km, 0.78 ms below, L40S) and the cloud-terrain fringe open. The passes are additive and not yet wired into apps/stw, so the Dive does not regress. Cost fix is clouds-0010 (baked density volume). Layer stays M1. Wiring into apps/stw waits for clouds-0010 or runs behind a flag.
