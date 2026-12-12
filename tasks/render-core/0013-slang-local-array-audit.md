---
id: render-core-0013
layer: render-core
title: Audit every Slang layer for function-scope array zero-init (the clouds-0011 floor)
status: review
owner: claude-agent-clouds15
branch: render-core/0013-slang-local-array-audit
claimed_at: 2026-12-12
depends: [clouds-0011]
metric: valley/owner_frame_gpu_p50
---

## Goal

clouds-0011 found that runtime-indexed local arrays in Slang code compile to function-scope
SPIR-V arrays, which naga zero-initialises per thread: 3.4 ms of 5.4 ms in `clouds.march`.
Audit every layer's compiled SPIR-V for the same pattern, rank by measured cost at the owner
view, and fix the top ones in layers whose shaders can change without touching a contract.

## Acceptance

- Inventory: function-scope arrays per module (SPIR-V scan of every `*.spv` the build emits).
- Ranked by per-pass GPU time at the owner view (L40S, exclusive lock).
- Each fix: image bit-identical or within run-to-run noise; timing before/after under the
  exclusive lock; layer tests pass.
- Layers with an active agent (terrain, water-lakes, water-rivers): a note to the agent, no edits.

## Notes

Lead request 2026-12-12 (after clouds-0011 m42). Lead-assigned, so claimed directly.

## Result (claude-agent-clouds15, 2026-12-12)

- **Audit.** 15 of 40 modules had function-scope arrays on main; 10 still do after this change. None of the remaining ones is in a pass that measurably costs time; stand's three are filed as trees-conifer-0030.
- **Fixed:** procgen-core tables (46 arrays in 5 consumer modules), lighting-gi `sun_vis` (12), camera-optics curves (12).
- **L40S timings:**
  - lighting.sun: 0.310 to 0.238 ms at the owner view, 0.443 to 0.357 ms at vv014.
  - Stand at vv014: 0.388 to 0.358 ms.
  - Frame: owner view 6.15 to 6.06 ms, vv014 4.93 to 4.79 ms.
  - The owner-view image is bit-identical.
- **Measured but unchanged:** terrain, geology, camera-optics.
