---
id: spikes-s9
layer: spikes
title: "S9: one cloud ray marcher from orbit to inside a cloud, within budget"
status: claimed
owner: claude-agent-s9
branch: (agent worktree)
claimed_at: 2026-12-10
depends: [clouds-0001]
metric: clouds GPU ms p99 along orbit-to-inside path (<= 1.5 ms; <= 0.6 ms looking up from ground); temporal flicker; slab accuracy
---

## Question

See layers/clouds/README.md section on spike S9: can a single density function and ray marcher, with detail limited by pixel footprint, cover orbit to inside-a-cloud at 447 m/s and 13.4 km/s within the budget split (1.5 ms above 1 km, 0.6 ms at or below 1 km), without visible flicker from temporal reuse?

## Acceptance

As defined in the clouds spec's S9 section. Timings under exclusive tools/gpu-lock with clock verification; contact sheet and local video in the gallery.
