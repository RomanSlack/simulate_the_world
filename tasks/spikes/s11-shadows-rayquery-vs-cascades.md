---
id: spikes-s11
layer: spikes
title: "S11: ray-query shadows vs raster cascades on live, wind-moved geometry"
status: review
owner: claude-agent-light2
branch: worktree-agent-aad875f3b86118748
claimed_at: 2026-12-10
depends: [lighting-gi-0001]
metric: sun visibility GPU ms p99 incl. acceleration-structure rebuilds at 447 m/s (<= 0.80 ms), CPU ms (<= 0.15), VRAM (<= 256 MB), shadow accuracy vs reference
---

As defined in layers/lighting-gi/README.md (spike S11 section).

Result (2026-12-11): spikes/s11-shadows/README.md. Spec and acceptance criteria are in `s11-sun-visibility-rt-vs-raster.md` (same id).
