---
id: render-core-0013
layer: render-core
title: Audit every Slang layer for function-scope array zero-init (the clouds-0011 floor)
status: claimed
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
