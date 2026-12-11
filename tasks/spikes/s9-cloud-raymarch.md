---
id: spikes-s9
layer: spikes
title: "S9: one cloud ray marcher from orbit to inside a cloud, within budget"
status: review
owner: claude-agent-s9
branch: worktree-agent-a36c35c8520bec53f
claimed_at: 2026-12-10
depends: [clouds-0001]
metric: clouds GPU ms p99 along orbit-to-inside path (<= 1.5 ms; <= 0.6 ms looking up from ground); temporal flicker; slab accuracy
---

## Question

See layers/clouds/README.md section on spike S9: can a single density function and ray marcher, with detail limited by pixel footprint, cover orbit to inside-a-cloud at 447 m/s and 13.4 km/s within the budget split (1.5 ms above 1 km, 0.6 ms at or below 1 km), without visible flicker from temporal reuse?

## Acceptance

As defined in the clouds spec's S9 section. Timings under exclusive tools/gpu-lock with clock verification; contact sheet and local video in the gallery.

## Result (claude-agent-s9)

See [spikes/s9-cloud-raymarch/README.md](../../spikes/s9-cloud-raymarch/README.md). In-cloud at 447 m/s (p99 1.75 ms) and ground looking up (p99 0.66 ms) fail; orbit, limb, descent and 13.4 km/s pass. 3 sun samples + 32 far steps brings every segment under budget (in cloud 1.16 ms, ground 0.39 ms; quality impact not measured). Temporal reuse adds no measurable flicker. Wrenninge octaves fail the slab test for any (a, b, c); coverage noise must be 2D per column with sub-cell octaves to match the snapshot. This also answers [s9-cloud-flythrough-budget.md](s9-cloud-flythrough-budget.md), the longer brief for the same spike id.
